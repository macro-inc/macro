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
- `world`: a `ConnectorService` wired to all of the above.
- `tests/`: the service suites (flows, security, concurrency, properties,
  housekeeping, URL goldens, definition conformance) and the contract runs.

## Gotchas

- The service suites are red on purpose until the pipelines replace the
  `todo!()` bodies in `connector_core::service` and `connector_core::catalog`;
  the testkit's own tests and the contract suites must stay green.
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
- No sleeps and no wall clock: time is `ManualClock`, randomness `SeededIds`.

## Checks

- `cargo test -p connector_testkit --lib --test contracts` (green)
- `cargo test -p connector_testkit --no-fail-fast` (service suites red until implemented)
