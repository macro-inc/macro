# connector_service

The connector service binary: wires `connector_outbound`'s adapters and the
definitions in `connector_defs` to `connector_core`, serves `connector_inbound`'s
two routers and runs the housekeeping scheduler. Crates:
[`crates/connector`](../../crates/connector/AGENTS.md).

## Map

- `src/main.rs`: config, telemetry, `app::run`. Keep it thin.
- `src/config.rs`: `Config` (`macro_config`) checked into `Settings` once at
  startup; every refusal is a `ConfigError` naming the variable.
- `src/app.rs`: the composition root (pools, migrations, secrets, adapters,
  catalog check, both listeners, scheduler, graceful shutdown).
- `src/scheduler.rs`: one tokio task per job, one root span per round.
- `src/health.rs`: `GET /health` on both ports, answered without the core.

Configuration (every variable, the typed URLs) and the exact local run
(Postgres and LocalStack in docker, fake secrets, expected log): [README.md](README.md).

## Gotchas

- TEMPORARY, until connector-core lands its pipelines: `DefinitionCatalog::check`
  and `Housekeeping` are `todo!()`, so a normal boot panics at the catalog
  check (and exits). `CONNECTOR_TEMPORARY_SKIP_CORE_CHECK=true` (local only)
  skips the check and the refresh/expiry jobs; `/health` then answers 503 so
  the process never claims to be healthy. Delete the flag,
  `Health::CoreUnchecked` and the two `TEMPORARY` branches in `app.rs` when
  the core lands.
- `CIMD-PARTITIONS` in `app.rs`: the partitions are parsed and kept; pass
  them as `ServiceConfig::cimd_partitions` once the core adds that field.
- Once the catalog check is real, it reads every definition's secrets, so the
  local secrets file needs fake entries for the providers that require them.
- The private router never faces the internet: only `PORT` goes on the
  internal load balancer.
- A round is never cancelled mid-way; shutdown waits up to 20 s for rounds.

## Checks

- `cargo test -p connector_service` (config, health, scheduler; no database)
- `cargo clippy -p connector_service --all-targets`
- The local run in [README.md](README.md), then `curl` both `/health` routes.
