# connect_service

## What it is

Macro Connect's HTTP service, imported whole from its own repository: the
public catalog, connect sessions and vendor OAuth, encrypted grants, the MCP
gateway, Connect's own API connectors, accounts, metering, `/admin` and the
site. The package is `connect_service`; the binary is still `connect_api`
(runbooks, the ECS container and its log streams use that name).

## Start here

- [README.md](README.md): every route, config key, CLI subcommand and gotcha.
- `src/main.rs` (startup, router, CLI), `src/domain*` (use cases and ports),
  `src/outbound*` (Postgres, vendor OAuth, KMS, REST clients), `src/mcp*`
  (gateway and API connectors), `migrations/` (Connect's own database).

## Boundaries

- Connect crates use Macro's platform crates only; Macro crates use
  `connect_client` only (`cargo x deps`, ast-grep `rust-connect-public-client`).
- Frozen while it is split up: routes, status and error codes, wire JSON,
  migrations, and the `grant refresh ok|failed|unavailable` log lines that
  CloudWatch metric filters match.

## Checks

- `DATABASE_URL=<a Postgres you may create databases on> cargo nextest run
  --all-features -p connect_service`. Each test makes its own database from
  `template0`; never point it at MacroDB's server in a way that shares one.

## Gotchas

- Queries are runtime-checked (`#[expect(clippy::disallowed_methods)]`) until
  they move to their own crate with an offline cache; don't add `query!` here.
- Connect builds in Macro's workspace: serde_json keeps key order
  (`preserve_order`) and reqwest has `gzip`; the gateway client turns it off.
- Imported once from macro-connect (commit in
  `connect/tooling/import/code/UPSTREAM`); this copy is the source now. Port
  an upstream change by hand (`connect/docs/monorepo.md`).
- Config is still Connect's own (`connect_platform` `ConfigLoader`, a few
  `std::env::var` under `#[expect]`), not `MacroConfig` (CS-14), until the
  platform move; follow the existing pattern here until then.
