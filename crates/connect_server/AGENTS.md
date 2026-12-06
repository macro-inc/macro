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
- `connect_platform` (config loader, telemetry, HTTP tracing) is used only here
  and in the binary.
