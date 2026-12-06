# connect_service

## What it is

Macro Connect's HTTP service binary, `connect_api` (runbooks, the ECS container
and its log streams use that name). It parses its arguments, loads config and
telemetry, and runs `connect_server` or one of its subcommands.

## Start here

- [README.md](README.md): every route, config key, CLI subcommand and gotcha.
- The code is in the Connect crates: `connect_server` (config, router, serving,
  CLI, whole-app tests), and the contexts it composes: `connect_core`,
  `connect_site`, `connect_accounts`, `connect_admin`, `connect_connections`,
  `connect_gateway`, `connect_api_connectors`, `connect_store` (migrations).

## Boundaries

- Connect crates use Macro's platform crates only; Macro crates use
  `connect_client` only (`cargo x deps`, ast-grep `rust-connect-public-client`).
- Frozen: routes, status and error codes, wire JSON, migrations, config keys,
  `/openapi.json`, and the `grant refresh ok|failed|unavailable` log lines
  that CloudWatch metric filters match.

## Checks

- `cargo run -p connect_service -- totp-code` (and the other subcommands) runs
  the binary; tests are in the crates (`cargo nextest run -p connect_server`).

## Gotchas

- Imported once from macro-connect (commit in
  `connect/tooling/import/code/UPSTREAM`), then split into the crates; port
  an upstream change by hand (`connect/docs/monorepo.md`).
- Telemetry is `macro_entrypoint`, with metrics export off (no collector
  runs beside Connect). `ENVIRONMENT=dev|prod` (or unset) logs JSON lines to
  stdout, which CloudWatch metric filters read; `local` logs pretty and exports
  over OTLP only when `OTEL_EXPORTER_OTLP_ENDPOINT` is set. ECS sets
  `OTEL_TRACES_SAMPLER=always_off` until a collector sidecar exists.
- `mint-operator-key`, `mint-totp-secret` and `totp-code` print before any
  telemetry or config, so scripts read clean stdout.
