# teammates_control

## What it is

The agent teammates control plane (layers: core, inbound): one typed command, `AdminCommand`, for
everything an operator changes about teammates' infrastructure, served by
agent_harness_service at `POST /internal/admin` (internal key only) and sent
by `tooling/teammates_admin`. Design: [teammates control plane](../../../docs/design/teammates-control-plane.md).

## Start here

- `core/src/command.rs`: `AdminCommand` / `AdminOutcome`, one variant per
  area, each the owning crate's own command type (`runtime`:
  `hosted_runtimes_core::runtime_admin`). Flat JSON: `area` next to the
  area's `command` (or `outcome`) tag and fields.
- `core/src/control_plane.rs`: `ControlPlane::run`, the exhaustive dispatch
  and the `teammates.admin` span (`area`, `command`, `target`, `outcome`).
- `core/src/error.rs`: `AdminError`, the same refusals for every area.
- `inbound/src/admin_router.rs`: the route, its status per `AdminError`, and
  `AdminApi` (OpenAPI).
- `core/src/runtime_area.rs`: the `runtime` area's port impl over
  `hosted_runtimes_core`'s admin service, mapping its errors onto `AdminError`
  (in core: the impl of this crate's port for another crate's type must live
  here, and it does no I/O). No outbound layer.

## Recipes

- Add an area: its command, outcome and handler in the owning crate's
  domain (tested there) → a port in `core/src/ports.rs` → a variant in
  `AdminCommand` and `AdminOutcome` → the impl in `core/src/` → the
  example match in `inbound/src/admin_router/test.rs` → the composition in
  agent_harness_service → a `teammates_admin` subcommand.

## Checks

- `cargo test -p teammates_control_core -p teammates_control_inbound`
- `cargo test -p hosted_runtimes_core runtime_admin`

## Gotchas

- Every write carries the state it was decided from (`expected`), and a
  destructive one the id the operator typed (`confirm`); the handler checks
  both, not the CLI.
- Outcomes and errors carry ids, versions and counts only: never a presigned
  URL or other request content.
