# mj

Heavy `just` recipes use `mj --name <key> --cpus <n> --mem <size> --io <n> --placement <any|local-only> -- <command>`.
mj preserves output, exit codes and signals, sending wall time, CPU, memory,
IO, pressure, kache hits, expected sizes and outcome as a span and delta metrics
(OTLP/HTTP protobuf) to the local build telemetry collector
(`tooling/local_telemetry_config`) for the Builds dashboard
(`infra/stacks/observability/nixos/grafana-provisioning/builds-dashboard.json`).

## How it works

1. With user systemd, the outer run uses an unlimited `systemd-run --user
   --scope` (`src/outbound/scope.rs`); elsewhere a plain child.
2. The child gets `TRACEPARENT` and `MJ_ACTIVE`, so a nested mj sends a child
   span only (no scope, no metrics).
3. After exit mj reads the cgroup (or `getrusage`) and exports on a helper
   thread via blocking ureq, waiting ≤ 500 ms (`src/outbound/telemetry.rs`).

## Start here

`inbound/` (clap, dispatch), `core/` (use case, ports, resources, report; no IO),
`outbound/` (process, scope, host, kache, settings, telemetry); `main.rs` wires
them. The run is `src/core/measurement.rs`; attributes, metrics and the bounded
label set live in `src/core/report.rs`; sizing types live in `src/core/resources.rs`.

## Recipes

- Wrap as `mj --name <dir>-<recipe> --cpus <n> --mem <size> --io <n> --placement <any|local-only> -- <command>`
  after `VAR=value`. Keys are `[a-z0-9._-]` (≤ 64), never built from arguments.
  Wrap builds, checks, lints, tests and `run_local`/`stack`, not dev servers.
- Sizing (`--cpus`, `--mem` binary `K/M/G/T`, `--io` `0..=16`, `--placement`
  `any|local-only`, defaulting to `local-only`) goes on the span (`mj.expected.*`),
  never on metric labels. Metric labels stay a small fixed set.

## Checks

- `cargo test` here (fake-port core tests) or `nix build .#checks.x86_64-linux.mj`.
- A loopback `endpoint` in `~/.config/macro/local-telemetry.toml` sends locally.

## Gotchas

- Off under `CI` and `MACRO_LOCAL_TELEMETRY=off`. Missing settings or 401/403
  fetches a token in a detached process without waiting.
- Failed exports back off 5 min (`~/.local/state/mj`); the next success reports
  drops. Delta metrics: query with `sum_over_time`, not `rate`; find runs via
  traces (`mj.name`).
- Keep `opentelemetry*` versions aligned with the root workspace (repo check).
- kache counts cover the run's whole worktree.
