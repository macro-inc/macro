# mj

## What it is

Step 1 of the build cluster: every heavy `just` recipe runs its heavy command as
`mj --name <key> -- <command>`. mj runs it locally, exactly as before (same
output, exit code and signals), records wall time, CPU, peak memory, IO,
pressure, kache hits and outcome, and sends one span plus OTLP metrics to the
devbox collector, which feeds the Grafana "Builds" dashboard
(`docker/lgtm/dashboards/builds.json`). Step 2 sends the same command to a
cluster instead: a second `run::Executor` beside `LocalExecutor`.

## How it works

1. Outermost run, Linux with a user systemd: mj re-runs itself under
   `systemd-run --user --scope --unit mj-<key>-<id>` (no limits) and passes the
   inner mj's exit code on (`src/scope.rs`). Elsewhere (CI, macOS) it runs the
   command as a plain child.
2. The run spawns the command with `TRACEPARENT` (its span) and `MJ_ACTIVE`, so
   an mj inside it is `nested`: a child span, no scope, no metrics.
3. After exit it reads the scope's cgroup files (or `getrusage`) and exports
   within 200 ms (`src/export.rs`).

## Start here

- `src/main.rs`: modes and the run sequence.
- `src/report.rs`: every span attribute and metric, and the bounded label set.

## Recipes

- Wrap a recipe line: `mj --name <dir>-<recipe> -- <command>`, after any
  `VAR=value` prefix. Names are stable keys (`[a-z0-9._-]`, ≤ 64), never built
  from arguments. Wrap build, check, lint and test commands and `run_local` /
  `stack` (one span for the whole stack session, its processes in the scope),
  not dev servers or one-off tools.
- New metric label: only values from a small fixed set; free text goes on the
  span (`Report::span`).

## Checks

- `cargo test` in `tooling/mj` (own workspace and lockfile), or
  `nix build .#checks.x86_64-linux.mj`.
- Point a run at a local collector:
  `OVERRIDE_MJ_COLLECTOR_URL=http://localhost:4318 mj --name x -- true`.

## Gotchas

- Metrics are OTLP delta temporality; Prometheus stores them only with
  `--enable-feature=otlp-native-delta-ingestion` (the `lgtm` compose service sets
  it). Query with `sum_over_time`, not `rate`/`increase`.
- The dev shell builds mj from `nix/cloud-storage.nix` (`mj`), so recipes need
  `nix develop`, as CI has.
- After a failed export mj skips exporting for 5 minutes (`~/.local/state/mj`)
  and counts drops; the next export that gets through reports them.
- kache counts are the compiles whose workspace root is in the run's
  worktree, so two builds at once in one worktree each count both.
- Pyroscope links filter on `cgroup_path`, which a cgroup-aware profiler must
  set (none feeds the local Pyroscope yet).
