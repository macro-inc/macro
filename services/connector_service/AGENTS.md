# connector_service

The connector service binary: wires `connector_outbound`'s adapters and the
definitions in `connector_defs` to `connector_core`, serves `connector_inbound`'s
two routers and runs the housekeeping scheduler. Crates:
[`crates/connector`](../../crates/connector/AGENTS.md).

## Map

- `src/main.rs`: config, telemetry, `app::run`, or `migrate` (only the
  database URL). Keep it thin.
- `src/config.rs`: `Config` (`macro_config`) checked into `Settings` once at
  startup; every refusal is a `ConfigError` naming the variable.
- `src/app.rs`: the composition root (pools, migrations, secrets, adapters,
  catalog check, both listeners, scheduler, graceful shutdown).
- `src/scheduler.rs`: one tokio task per job, one root span per round.
- `src/health.rs`: `GET /health` on both ports, answered without the core.
- `local/`: `run.sh` (the one-command local run) and its `compose.yaml`.

Configuration (every variable, the typed URLs) and the exact local run
(Postgres and LocalStack in docker, fake secrets, expected log): [README.md](README.md).

## Gotchas

- Boot runs `DefinitionCatalog::check`, which reads every definition's
  secrets; any problem stops the boot, one `provider: where: problem` line
  each. A new definition needs its secrets in every deployment's secrets and
  a fake entry in `secrets.example.json`, or the service won't start.
- `/health` is always 200: it is served only after every startup check.
- `ConnectorEventsUrl` is cognition's public `POST /connectors/events`
  (`service_urls`); the signature is its only gate. While it doesn't answer,
  every delivery fails and the outbox holds events undelivered, retried with
  backoff and bounded: after `MAX_ATTEMPTS` a row gets `gave_up_at` and
  `last_error` and is logged at error, never deleted, so nothing is dropped
  silently (`connector_outbound::events`).
- The private router never faces the internet: only `PORT` goes on the
  internal load balancer.
- A round is never cancelled mid-way; shutdown waits up to 20 s for rounds.
- `OVERRIDE_CONNECTOR_HOSTED_URL`, `CONNECTOR_SESSION_PREFIX` and
  `CONNECTOR_CALLBACK_FORWARD` (refused unless local) exist only for a local
  run behind dev's callback forward (README); never set them in a deployed
  environment.

## Checks

- `cargo test -p connector_service` (config, health, scheduler; no database)
- `cargo clippy -p connector_service --all-targets`
- `local/run.sh` boots it from a clean state ([README.md](README.md)), its
  `curl`s pass (health 200 on both ports, `/providers` 401, the CIMD
  document) and `local/run.sh --down` removes it.
