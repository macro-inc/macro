# connector_e2e

The connector service's whole-stack suite, in one process: the
`connector_inbound` routers (driven with `oneshot`) over the real
`ConnectorService` and `DefinitionCatalog`, on every `connector_outbound`
Postgres adapter against a real Postgres, with the testkit's `FakeVendor` as
the only `Transport`. It proves what the testkit suites prove on in-memory
adapters also holds through HTTP and Postgres. Dev-only: never a dependency
of a shipped crate. Family guide: [`connector`](../../connector/AGENTS.md).

## Map

- `src/stack.rs`: `Stack`, wired as `services/connector_service/src/app.rs`
  wires the service. Stand-ins: `FakeKms` under `KmsVault`, the testkit's
  `MemSecrets`, `ManualClock`, `SeededIds`, and `Wire` (the `FakeVendor`,
  able to add a response header to proxied answers). Macro tokens are real
  `JwtMacroTokens` verifying `macro_auth` testing sessions.
- `src/api.rs`: the private API as Macro calls it; `src/browser.rs`: a
  browser on the public router (HTML forms, 303s, meta refresh, the vendor's
  consent page, the callback); `src/rows.rs`: the tables read raw;
  `src/leaks.rs`: canary scans over every HTTP answer, every row, every
  sealed column's bytes, stray requests and `tracing` output.
- `src/client.rs`: `EdgeClient`, the inbound port traits over the routers
  (`oneshot`, a Macro token minted per call from the env's
  `TestMacroTokens`), and `OverHttp`, the testkit `Implementation` that
  builds the core on an `Env` and puts it behind the routers, so the
  testkit's trait suites expand here unchanged (`tests/http.rs`).
- `tests/suite/`: one binary. `journey` (every testkit auth mode, begin to
  disconnect), `edges`, `concurrency`, `housekeeping`, `leaks`.

## Gotchas

- End every test with `stack.finish().await`: it runs the leak scan and
  closes both pools (the refresh lock has its own), so `#[sqlx::test]` can
  drop the database.
- `#[sqlx::test]` runs on a current-thread runtime: the concurrency cases
  race by interleaving at awaits (the vendor yields around token requests;
  lock waiters wait on Postgres), not on threads.
- An authorization server fetches the CIMD document through the public
  router (`fetch_document`, a `block_on` of a handler that does no I/O).
- Housekeeping has no route; tests call the port on `stack.service`.
- Several stacks on one database (seed sweeps) `rows::truncate` between
  seeds: `SeededIds` repeats IDs.
- HTTP readback (`client::screen`): the edge renders `Done` and
  `Step(Redirect)` alike (303, or meta refresh after a form post), so a
  redirect is `Done` when its target is a `callback_origins` origin or the
  service's `/installed`, else a step. `Field::config` isn't rendered and
  reads back `false`. A hosted error is a page with fixed text: only the
  `connector-error` kind and `Retry-After` survive (`Invalid` reads back
  as `HOSTED_INVALID`, `NeedsReauth`/`MissingScope` with empty payloads). `providers` acts for `providers-caller@example.com`
  (the route needs a user; the port has none). `Housekeeping` and
  `HostedFlow::page(Input::Callback)` have no route: the first goes to the
  core, the second is `Invalid`.
- An unmarked non-2xx from the edge (no `connector-error`) panics, except
  a route miss (404/405), which is `NotFound`; on the proxy an unmarked
  404 is the provider's and comes back as a response.

## Checks

- Needs a Postgres 14+ (no pgvector), e.g. `docker run -d --name <x> -e
  POSTGRES_PASSWORD=password --shm-size=1g -p 127.0.0.1:<port>:5432
  postgres:14 -c max_connections=500`. Then, in `nix develop` with
  `SQLX_OFFLINE` unset: `DATABASE_URL=postgres://postgres:password@127.0.0.1:<port>/postgres
  cargo test -p connector_e2e`.
