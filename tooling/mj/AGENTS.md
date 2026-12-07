# mj

Heavy `just` recipes use `mj --name <key> -- <command>`. mj preserves output,
exit codes and signals, and sends wall time, CPU, memory, IO, pressure, kache
hits and outcome as a span and delta metrics (OpenTelemetry SDK,
OTLP/HTTP protobuf) to the local build telemetry collector
(`tooling/local_telemetry_config`), for the Builds dashboard
(`infra/stacks/observability/nixos/grafana-provisioning/builds-dashboard.json`).

## How it works

1. With user systemd, the outer run uses an unlimited `systemd-run --user
   --scope` (`src/outbound/scope.rs`); elsewhere a plain child.
2. The child gets `TRACEPARENT` and `MJ_ACTIVE`, so an mj inside it is
   `nested`: a child span, no scope, no metrics.
3. After exit mj reads the cgroup (or `getrusage`) and exports on a helper
   thread through blocking ureq, waiting at most 500 ms
   (`src/outbound/telemetry.rs`).

## Start here

`inbound/` (clap, mode), `core/` (the use case, its ports, the report; no IO),
`outbound/` (process, scope, host, kache, settings, telemetry); `main.rs` wires
them. The run is `src/core/measurement.rs`; every attribute, metric and the
bounded label set is `src/core/report.rs`.

## Recipes

- Wrap a recipe line as `mj --name <dir>-<recipe> -- <command>`, after any
  `VAR=value`. Names are stable keys (`[a-z0-9._-]`, ≤ 64), never built from
  arguments. Wrap builds, checks, lints, tests and `run_local`/`stack`, not dev
  servers or one-off tools.
- A metric label takes values from a small fixed set; free text goes on the span.

## Checks

- `cargo test` here (fake-port core tests) or `nix build .#checks.x86_64-linux.mj`.
- A loopback `endpoint` in `~/.config/macro/local-telemetry.toml` sends to a
  local collector.

## Gotchas

- Off under `CI` and with `MACRO_LOCAL_TELEMETRY=off`. With no settings file,
  or after a 401/403, mj fetches a token in a detached process; it never waits.
- A failed export backs off 5 minutes (`~/.local/state/mj`); the next export
  that gets through reports the drops.
- Delta metrics: query with `sum_over_time`, not `rate`. No exemplars: find a
  run through traces (`mj.name`).
- Keep the `opentelemetry*` versions on the root workspace's (a repo check).
- kache counts cover the run's whole worktree.
