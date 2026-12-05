# teammates_control

The agent teammates control plane: one typed `AdminCommand` per operator
change, served by agent_harness_service at `POST /internal/admin` and sent by
`tooling/teammates_admin`. Only `TEAMMATES_OPERATOR_KEY`
(`x-teammates-operator-key`) is accepted, never the shared internal API key.
Design: [teammates control plane](../../../../docs/design/teammates-control-plane.md).
Layers: core/inbound/outbound.

## Start here

- `core/src/command.rs`: `AdminCommand` / `AdminOutcome`, one variant per
  area, each the area's own command type. Flat JSON: `area` next to the area's
  `command` (or `outcome`) tag and fields.
- `core/src/control_plane.rs`: `ControlPlane::new(audit, runtime)`, every
  other area `Unbuilt` (`notYet`) until `with_<area>` sets it; the exhaustive
  dispatch and the `teammates.admin` span. A command runs only once its
  `requested` row is in `teammates_admin_audit` (`outbound/src/pg_audit.rs`,
  insert only), with its reason and `dry_run` (`AdminCommand::dry_run`); then
  a `finished` row. `Actor` (`core/src/audit.rs`): a GitHub run or operator, never a name.
- `inbound/src/admin_router.rs`: the route over any `AdminCommands`, its
  status per `AdminError`, and `AdminApi`; `core/src/wire.rs`: the CLI's headers.
- `core/src/{runtime,hosts,computers}_area.rs`: those areas' port impls over
  `hosted_runtimes_core`'s admin services (no I/O; orphan rule: core).

## Recipes

- Add an area: its command, outcome and handler in the owning crate's domain
  (tested there) → its types in `core/src/areas/<area>.rs` (its port,
  `AdminCommand` variant and `Unbuilt` impl exist) → its impl → the
  example match and a recorder in `inbound/src/admin_router/test.rs` →
  `.with_<area>(...)` in the harness's `runtime_operations.rs` → a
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
- `mail` runs in email_service, which holds the provider key:
  `outbound/src/mail.rs` forwards it to `POST /internal/admin/mail` with the
  internal key, mapping `MailAdminRefusal` to `AdminError`; its types are
  `agent_mailbox`'s. A release's target is never recorded (it is an email).
