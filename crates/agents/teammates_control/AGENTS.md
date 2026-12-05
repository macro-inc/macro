# teammates_control

The agent teammates control plane: one typed `AdminCommand` per operator
change, served by agent_harness_service at `POST /internal/admin` and sent by
`tooling/teammates_admin`. Only `TEAMMATES_OPERATOR_KEY`
(`x-teammates-operator-key`) is accepted, never the shared internal API key.
Design: [teammates control plane](../../../docs/design/teammates-control-plane.md).
Layers: core/inbound/outbound.

## Start here

- `core/src/command.rs`: `AdminCommand` / `AdminOutcome`, one variant per
  area, each the area's own command type. Flat JSON: `area` next to the area's
  `command` (or `outcome`) tag and fields.
- `core/src/control_plane.rs`: the exhaustive dispatch and the
  `teammates.admin` span. A command runs only once its `requested` row is in
  `teammates_admin_audit` (`outbound/src/pg_audit.rs`, insert only); a
  `finished` row follows. `Actor` (`core/src/audit.rs`) is a GitHub run or an
  operator, never a name.
- `inbound/src/admin_router.rs`: the route, its status per `AdminError`, and
  `AdminApi`; `core/src/wire.rs`: the headers the CLI shares.
- `core/src/runtime_area.rs`: the `runtime` area's port impl over
  `hosted_runtimes_core`'s admin service (no I/O, so it lives in core).

## Recipes

- Add an area: its command, outcome and handler in the owning crate's domain
  (tested there) → a port in `core/src/ports.rs` → `AdminCommand` /
  `AdminOutcome` variants → its impl → the example match in
  `inbound/src/admin_router/test.rs` → the harness composition → a
  `teammates_admin` subcommand.

## Checks

- `cargo test -p 'teammates_control_*'` (`SQLX_OFFLINE` unset)

## Gotchas

- A command with no fields is an empty struct variant (`desired {}`): serde
  ignores stray fields on an internally tagged unit variant.
- Writes carry the state they were decided from (`expected`); destructive ones
  the typed id (`confirm`). The handler checks both, not the CLI.
- Outcomes and errors carry ids, versions and counts only, never request
  content such as a presigned URL.
