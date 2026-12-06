# connect_server

## What it is

Macro Connect's composition root: config, the router composed from each
context's (same routes, layers and order), the OpenAPI document, serving, the
CLI subcommands, vendor mocks for local runs, SES, and every whole-app test.

## Scope

- Owns: `config`, `router::{Components, router}`, `openapi`, `run`, `cli`,
  `vendor_mocks`, `outbound::ses`, and the `*_test.rs` files.
- Not here: route handlers → the context crates; the binary →
  `services/connect_service`.

## Checks

- `DATABASE_URL=<a Postgres you may create databases on> cargo nextest run -p
  connect_server`. `fuzz_test` and `vendor_mock_test` replay hints name this
  package.

## Gotchas

- `/openapi.json` must stay byte for byte: each context's paths merge into
  `ApiDoc`, whose title stays `connect_service`.
- Tests reach private items through the context crates' `test-support`
  features (dev-dependencies only); never move a whole-app test back into a
  context crate.
- Config is `config::ConnectEnv` (`macro_config`), loaded once by
  `config::load`: `APP_SECRETS_JSON` (composed by
  `infra/stacks/macro-connect`) is the only source when present, else the
  process env. Key names are frozen. No Doppler and no `macro_service_urls` for
  `CONNECT_PUBLIC_URL` (per stack); never branch on `Environment`.
- Own-app credentials come from `CONNECT_OWN_APP_CREDENTIALS`
  (`{"<app>": {"client_id", "client_secret", "retired"?: [...]}}`, `retired`
  being earlier clients whose grants still refresh), falling back per app to
  the old `<APP>_CLIENT_ID`/`_CLIENT_SECRET`/`_RETIRED_CLIENTS`. Drop that
  fallback, with infra's per-app keys, once the rollback baseline image reads
  the new key.
- `router::trace_layer` uses `macro_tower_layers`' handlers, not
  `MacroRequestIdAndTracingLayer`: its `x-request-id` would reach clients and,
  through the gateway, vendors. A path param holding a credential or an
  end-user id goes in `REDACTED_PATH_PARAMS`.
- On shutdown the grant sweep stops between rounds, never mid-refresh
  (`connect.grants.sweep` spans). No span, field or message may contain the
  `grant refresh ok|failed|unavailable` phrases: CloudWatch alarms count them.
