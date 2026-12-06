# Connect integration runner

## What it is

Test support: an opt-in runner that checks a running Connect service through
the public Rust client and HTTP endpoints, as a library behind a thin binary.
Workspace tests do not launch it.

## Start here

- `src/run.rs`: picks the mode from `Args` (`src/cli.rs`); `src/checks.rs`:
  the default checks and PASS/FAIL lines; `src/acceptance.rs`: `--acceptance`.
- `src/live.rs`: `--live`, a real read through Connect for one user's real
  connections (token export, then `initialize`, `tools/list`, and one read-only
  tool from its `READ_TOOLS` table, which `connect/tooling/macro-e2e.ts` parses
  from this file). The export also reads the vendor's own API once
  (`API_READS`, `src/live/api_reads.rs`) for every live API connector and every
  live app with `[api_key]`, whose export is the user's key; a test holds the
  table to both.
  Its `--json` report is a contract; see `connect/docs/testing.md`.
- `connections_listing` checks summary, connection listing, and user listing
  parameters for a fresh user.
- `../../connect/tooling/integration.sh`: `local` (`local.sh integration`: no
  mocks, placeholder own-app credentials), `local-acceptance` and `dev` entry
  points; each reads real vendors, so never from CI.
- `local-acceptance` checks DCR app authorize pages through local Connect;
  `dev` checks every live app against the public dev URL. An `[api_key]` app
  (Granola) stops at Connect's key page, before its OAuth consent: the page
  asks for the key and refuses one without the vendor's prefix, which never
  reaches the vendor; only a real user has a real key.
- Each local run starts its own Postgres 17 from `connect/docker-compose.yml`;
  `CONNECT_DATABASE_URL` names a running server instead.

## Scope

- Owns: live-service integration scenarios.
- Not here: API behavior or registry definitions.

## Checks

- `connect/tooling/integration.sh local`
- `cargo nextest run -p connect_integration`
- `cargo clippy -p connect_integration --all-features --all-targets -- -D warnings`
