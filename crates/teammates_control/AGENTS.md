# teammates_control

The agent teammates control plane: one typed `AdminCommand` per operator
change, served by agent_harness_service at `POST /internal/admin` and sent by
`tooling/teammates_admin`. Only `TEAMMATES_OPERATOR_KEY`
(`x-teammates-operator-key`) is accepted, never the shared internal API key.
Design: [teammates control plane](../../docs/design/teammates-control-plane.md).

## Start here

- `src/domain/command.rs`: `AdminCommand` / `AdminOutcome`, one variant per
  area, each the area's own command type. Flat JSON: `area` next to the area's
  `command` (or `outcome`) tag and fields.
- `src/domain/control_plane.rs`: `ControlPlane::new(audit, runtime)`, every
  other area `Unbuilt` (`notYet`) until `with_<area>` sets it; the exhaustive
  dispatch and the `teammates.admin` span. A command runs only once its
  `requested` row is in `teammates_admin_audit` (`outbound/pg_audit.rs`,
  insert only), with its reason and `dry_run` (`AdminCommand::dry_run`); a
  `finished` row follows. `Actor` (`domain/audit.rs`) is a
  GitHub run or an operator, never a name.
- `src/inbound/admin_router.rs`: the route over any `AdminCommands`, its
  status per `AdminError`, and `AdminApi`; `src/wire.rs`: the headers the CLI
  shares.

## Recipes

- Add an area: its command, outcome and handler in the owning crate's domain
  (tested there) → its types in `domain/areas/<area>.rs` (its port,
  `AdminCommand` variant and `Unbuilt` impl exist) → `outbound/` impl → the
  example match and a recorder in `inbound/admin_router/test.rs` →
  `.with_<area>(...)` in the harness's `runtime_operations.rs` → a
  `teammates_admin` subcommand.

## Checks

- `cargo test -p teammates_control --all-features` (`SQLX_OFFLINE` unset)

## Gotchas

- A command with no fields is an empty struct variant (`desired {}`): serde
  ignores stray fields on an internally tagged unit variant.
- Writes carry the state they were decided from (`expected`); destructive ones
  the typed id (`confirm`). The handler checks both, not the CLI.
- Outcomes and errors carry ids, versions and counts only, never request
  content such as a presigned URL.
- `mail` runs in email_service, which holds the provider key:
  `outbound/mail.rs` forwards it to `POST /internal/admin/mail` with the
  internal key and maps its `MailAdminRefusal` to `AdminError`. Its types are
  `agent_mailbox`'s, re-exported. A release's target is never recorded: an
  agent's user id is an email.
