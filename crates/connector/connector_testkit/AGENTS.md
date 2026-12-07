# connector_testkit

Test doubles and suites for the connector service; a dev-only crate (never a
normal dependency of a shipped crate). Family guide: [`connector`](../connector/AGENTS.md).

## Map

- `adapters`, `clock`, `ids`, `canary`: an in-memory adapter for every outbound
  port, a manual clock, seeded randomness, canary secrets.
- `contracts`: one suite per outbound port, generic over the port; the
  production adapters in `connector_outbound` run the same suites.
- `vendor`: `FakeVendor`, a strict simulated vendor behind `Transport`;
  `browser`: drives the hosted connect page against it; `modes`: one definition
  and vendor profile per auth mode.
- `world`: `Env` (all of the above: clock, ids, canaries, vendor, every
  outbound fake, config, modes, installed secrets); the `Implementation`
  factory that builds the inbound ports (`Inbound`) on it; `InProcess`
  (`ConnectorService` on a `DefinitionCatalog`, the only place either is
  named); `World`, one implementation on one `Env` (derefs to it).
- `suites`: every service suite (flows, security, concurrency, properties,
  housekeeping, URL goldens, definition conformance, and `connector_defs`'
  live definitions and goldens) as cases `pub async fn case(imp: &dyn
  Implementation)`, plus one macro per suite (`flows_suite!`, ...,
  `live_urls_suite!`; `service_suites!` for all) that expands its cases
  into tests for one implementation.
- `tests/`: each suite's macro for `InProcess`, and the contract runs.

## Suites and implementations

- A case builds `World`s with the `imp` it's given, drives only the five
  inbound traits (`world.service`, an `Inbound`) and `ClientMetadata`, and
  observes through the `Env`'s fakes (events, audit, rows, sessions,
  vendor stats). It never names `ConnectorService`, `DefinitionCatalog` or
  `InProcess`; what only one implementation can be asked
  (`DefinitionCatalog::check`) is that implementation's own test
  (`connector_defs/tests/catalog.rs`).
- A new case is a `pub fn` in `src/suites/<suite>.rs` and a line, with its
  test attributes, in that suite's macro in `src/suites.rs`; the lib test
  `every_suites_macro_lists_exactly_its_cases` fails if they differ.
- To plug in an implementation: implement `Implementation::build(&Env) ->
  Inbound` on exactly the env's fakes (`env.ports()`, `env.catalog_env()`,
  `env.defs()`, `env.config`, `env.tokens` for Macro auth), and
  `ClientMetadata` (by host and partition). `World::build` asks it for every
  served CIMD document up front, since `FakeVendor`'s fetch is synchronous.
  Then `connector_testkit::service_suites!(MyImpl::new())` in a test binary
  (needs `tokio` with `macros` and `rt-multi-thread`). `connector_e2e` does
  this for the HTTP edge.

## Gotchas

- Every fake secret comes from `Canaries`, so a scan can prove none left the core.
- What the pipelines must do to satisfy `FakeVendor` (client IDs, secret key
  names, token request shape, callback parameters) is listed under "What the
  service must match" in `src/vendor.rs`; change both together.
- A definition with an `alias` leaves sections out: `Mode::def` is the file
  as written (what the catalog gets), `Mode::resolved` has them filled
  (`defs::resolve`; what the vendor plays and helpers read). An alias that
  inherits `connect` shares its parent's OAuth app, so its parent's vendor
  plays it and secrets live under the parent's ID; a `World` with the alias
  needs the parent installed too.
- `Transport`'s contract runs on `FakeVendor` in the lib tests
  (`contracts::transport`), not in `tests/contracts.rs`.
- The testkit installs the process-global tracing subscriber that canary scans
  read (`Canaries::new`); set `RUST_LOG` to print logs, never install another.
- A successful flow stores nothing until `Connect::confirm`: the world's
  helpers (`connect`, `connect_by_hand`, `arrive`, `submit`) act as Macro's
  web app and confirm as the user who began the session; `arrive_unconfirmed`
  and `submit_unconfirmed` stop at the `Done` screen for tests of who may
  confirm. A confirm code read (`World::confirm_code`) becomes a canary, and
  noted text hides `confirm=` values, so the scans prove the code went
  nowhere but Macro's landing.
- No sleeps and no wall clock: time is `ManualClock`, randomness `SeededIds`.

## Checks

- `cargo test -p connector_testkit` (every suite green)
- `cargo test -p connector_testkit --test concurrency -- --ignored` (the
  1,000-seed refresh race; slow, so not in the default run)
- `cargo test -p connector_defs` (the live-definition suites and the
  catalog's own checks)
