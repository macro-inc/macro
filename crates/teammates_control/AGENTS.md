# teammates_control

## What it is

The agent teammates control plane: one typed command, `AdminCommand`, for
everything an operator changes about teammates' infrastructure, served by
agent_harness_service at `POST /internal/admin` and sent by
`tooling/teammates_admin`. Only the operator key (`TEAMMATES_OPERATOR_KEY`,
header `x-teammates-operator-key`) is accepted, never the internal API key
other services share. Design: [teammates control plane](../../docs/design/teammates-control-plane.md).

## Start here

- `src/domain/command.rs`: `AdminCommand` / `AdminOutcome`, one variant per
  area, each the owning crate's own command type (`runtime`:
  `hosted_runtimes::domain::runtime_admin`). Flat JSON: `area` next to the
  area's `command` (or `outcome`) tag and fields.
- `src/domain/control_plane.rs`: `ControlPlane::run`, the exhaustive dispatch
  and the `teammates.admin` span (`command_id`, `area`, `command`, `target`,
  `actor`, `github_run_id`, `outcome`). A command runs only once its
  `requested` audit row is written (`AdminAudit`, `outbound/pg_audit.rs`,
  table `teammates_admin_audit`, insert only); a `finished` row follows.
- `src/domain/audit.rs`: `Actor` (a GitHub run by `GITHUB_RUN_ID`, header
  `x-teammates-github-run`, or an operator; never a name) and `AuditRecord`.
- `src/wire.rs`: the headers, shared with the CLI.
- `src/domain/error.rs`: `AdminError`, the same refusals for every area.
- `src/inbound/admin_router.rs`: the route, its status per `AdminError`, and
  `AdminApi` (OpenAPI).
- `src/outbound/`: one port impl per area over the owning crate's admin
  service, mapping its errors onto `AdminError`.

## Recipes

- Add an area: its command, outcome and handler in the owning crate's
  domain (tested there) → a port in `src/domain/ports.rs` → a variant in
  `AdminCommand` and `AdminOutcome` → the impl in `src/outbound/` → the
  example match in `inbound/admin_router/test.rs` → the composition in
  agent_harness_service → a `teammates_admin` subcommand.

## Checks

- `cargo test -p teammates_control --all-features` (`SQLX_OFFLINE` unset)
- `cargo test -p hosted_runtimes runtime_admin`

## Gotchas

- Every write carries the state it was decided from (`expected`), and a
  destructive one the id the operator typed (`confirm`); the handler checks
  both, not the CLI.
- Outcomes and errors carry ids, versions and counts only: never a presigned
  URL or other request content.
