# connector_testkit

Test doubles and suites for the connector service; dev-only (never a normal
dependency of a shipped crate). Family guide: [`connector`](../connector/AGENTS.md).

## Map

- `adapters`, `clock`, `ids`, `canary`: in-memory outbound adapters, a
  manual clock, seeded randomness, canary secrets.
- `contracts`: one suite per outbound port, generic over the port (the
  `connector_outbound` adapters run them too).
- `vendor`: `FakeVendor`, a strict simulated vendor; `browser` drives the
  hosted page against it; `modes`: a definition and profile per auth mode.
- `world`: `Env` (every fake), the `Implementation` factory building the
  inbound ports on it (`InProcess` = the core), `World` = one of each.
- `suites`: every service suite as cases over `&dyn Implementation`, and a
  macro per suite (`service_suites!` for all) expanding them into tests;
  `tests/` is those macros for `InProcess`. How to plug in an
  implementation: the `suites` and `world` module docs.

## Gotchas

- Suites drive only the inbound traits and observe through the `Env`'s
  fakes; never name `ConnectorService`, `DefinitionCatalog` or `InProcess`
  under `src/suites/` (catalog checks: `connector_defs/tests/catalog.rs`).
- A new case is a `pub fn` in its suite module plus a line in its macro in
  `src/suites.rs`; a lib test fails if they differ.
- `caller_suite!` (audit fields through `Proxy::call_as`) is not in
  `service_suites!`: an implementation still on the port's default
  `call_as` fails it. Expand it yourself where `call_as` carries the caller.
- Flows store nothing until `Connect::confirm`; the world's helpers confirm
  as the user who began the flow (`*_unconfirmed` don't). Confirm codes
  become canaries when read.
- Every fake secret comes from `Canaries`; the testkit installs the global
  tracing subscriber the scans read (`RUST_LOG` prints; never install another).
- What `FakeVendor` demands of the pipelines is under "What the service must
  match" in `src/vendor.rs`; change both together.
- An `alias` definition omits sections: `Mode::def` is the file, `Mode::resolved`
  filled in. An alias inheriting `connect` uses its parent's app, so a
  `World` with it needs the parent installed.
- `Transport`'s contract runs on `FakeVendor` in the lib tests
  (`contracts::transport`), not in `tests/contracts.rs`.
- No sleeps or wall clock: `ManualClock`, `SeededIds`.

## Checks

- `cargo test -p connector_testkit -p connector_defs`
- `cargo test -p connector_testkit --test concurrency -- --ignored` (the
  1,000-seed race)
