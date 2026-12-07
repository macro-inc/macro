# connector_e2e

The connector service through its HTTP edge, in one process: the
`connector_inbound` routers (driven with `oneshot`) over the real core. Two
uses: the testkit's trait suites over HTTP (`OverHttp`), and a whole-stack
suite on the `connector_outbound` Postgres adapters (`Stack`). Dev-only.
Family guide: [`connector`](../../connector/AGENTS.md).

## Map

- `src/client.rs`: `EdgeClient` (the inbound port traits over the routers;
  how each call and page is read back is in its module docs) and
  `OverHttp`, the testkit `Implementation`. `tests/http.rs` expands
  `service_suites!` over it.
- `src/stack.rs`: `Stack`, wired as `services/connector_service` wires the
  service, on Postgres (fake KMS, `MemSecrets`, `ManualClock`, `SeededIds`,
  `FakeVendor`; real `ConnectorTokens` over a key pair made per stack, on
  the stack's clock: `Stack::token` mints one per call). `src/api.rs`, `src/browser.rs`:
  the private API and a browser on the public router (forms, 303s, meta
  refresh, the vendor's page, the callback, Macro's confirm); `src/rows.rs`:
  tables read raw; `src/leaks.rs`: canary scans.
- `tests/suite/`: `Stack`'s binary: `journey`, `edges`, `concurrency`,
  `housekeeping`, `leaks`.

## Gotchas

- End every `Stack` test with `stack.finish().await` (leak scan, then both
  pools closed so `#[sqlx::test]` can drop the database).
- `#[sqlx::test]` is current-thread: concurrency cases race at awaits.
- Housekeeping has no route: `EdgeClient` and `Stack` tests call the core.
- A flow connects only once Macro confirms it: `Stack::land` reads the
  landing's `confirm` code (a canary from then on; notes hide it in URLs).
- `EdgeClient` reads hosted pages back lossily: `Done` vs a step's redirect
  by target, `Field::config` as `false`, hosted errors by kind only.
- Seed sweeps on one database `rows::truncate` between seeds.

## Checks

- `cargo test -p connector_e2e --lib --test http` (no database).
- The `suite` binary needs Postgres 14+: in `nix develop` with
  `SQLX_OFFLINE` unset, `DATABASE_URL=postgres://...` `cargo test -p
  connector_e2e`.
