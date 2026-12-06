# connect_vendor_mock

## What it is

Stateful mocks of the vendors Connect connects to (OAuth server, MCP endpoint
or REST API), on loopback, for Connect's tests, fuzzing and mock-stack run.
The binary `connect-vendor-mocks` serves the whole fleet. Details and the
choices the mock makes: [README.md](README.md).

## Scope

- Owns: `profiles/<app>.toml` (one per live registry app) and
  `observations/<app>/` (recorded vendor responses every profile value comes
  from).
- Not here: the app definitions → `crates/connect_registry/apps/`.

## Checks

- `cargo nextest run -p connect_vendor_mock`
- `connect_service`'s `vendor_mock_test` holds each profile to its registry app.

## Gotchas

- A profile's `observed` paths are relative to the repository root, not to
  this crate; observation JSON is recorded data and is never edited by hand.
- Imported once from macro-connect (commit in
  `connect/tooling/import/code/UPSTREAM`); this copy is the source now. Port
  an upstream change by hand (`connect/docs/monorepo.md`).
