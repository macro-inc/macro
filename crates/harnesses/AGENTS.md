# harnesses

## What it is

Registration for user-run agent harnesses (macrod; "machines" in the product)
and hosted Macro computers: device-code pairing (create, approve, claim), the
usable list and teammate directory, team access, residents, revocation, provider
account logins, and the bound-agent list the daemon reconciles from.

## Start here

- `src/domain/service.rs`: pairing, listing, revocation and trusted hosted
  entry points (`create_hosted_pairing`, `revoke_hosted_harness`, …).
- `src/domain/tokens.rs`: harness token minting and verification.
- `src/domain/ports.rs` + `src/domain/models.rs`: repo port and model.
- `src/inbound/axum_router.rs`: the HTTP surface.
- `src/outbound/pg_harness_repo.rs`: Postgres adapter;
  `src/outbound/pg_harness_repo/hosted_pairing.rs`: hosted enrollment.
- `src/domain/account_logins.rs`: provider accounts and per-machine sign-ins.

## Scope

- Owns: registration, pairing, team access, the agent-binding list, provider
  account logins (`provider_accounts`, `harness_account_logins`).
- Direct grants and access requests → `crates/access_requests`
  (`ShareEntityType::Harness`, levels `view` and `edit`).
- Not here: running agent sessions or ACP → `crates/agent_session`,
  `coding_agent_worker`.

## Boundaries

- Depends on: `harness_id`, `harness_token`, `bot_id`, `macro_authorization`,
  `entity_access_db_utils`, `models_permissions`.
- Used by: `coding_agent_worker`, `bots` (`HarnessTeamAgents`), the hosted
  computer control plane.
- Other services' routes authorize through `authorize_harness(caller, id,
  HarnessPermission::{View, Use, Manage})`.

## Recipes

- Add a registration field or state: `src/domain/models.rs` →
  `src/domain/service.rs` → `src/outbound/pg_harness_repo.rs` →
  `src/inbound/axum_router.rs`.

## Checks

- `cargo test -p harnesses` (`SQLX_OFFLINE` unset).

## Gotchas

- The SQL functions `harness_access_level` and `harness_can_run` are the one
  rule for access and running; check `harness_can_run` wherever something runs.
  Never authorize from `Harness.owner` on a computer harness: it belongs to the
  computer's team, and the recorded buyer confers nothing.
- Computer harnesses refuse team access changes, direct shares and deletion by
  their owner or daemon (`HarnessError::ComputerHarness`, 409); releasing the
  computer retires them, and their agents stay bound for the release to delete.
- Trusted hosted entry points take no caller: only for in-process callers that
  already authorized the team admin, never an HTTP route.
- Hosted claims take the `hosted-enrollment:<computer UUID>` advisory guard
  before the harness lock and recheck the device-secret hash; retries rotate the
  secret or re-key while keeping owner, grants, bindings and computer identity.
- Approving a pairing refuses agent programs
  (`macro_authorization::is_program_run`, 403); opening a machine needs a human
  session. Agents can ask, never grant.
- Keep `constant_time_eq` for token checks. `HostedPairing.device_secret`
  redacts and zeroizes; call `expose()` only at enrollment boundaries.
- `Harness.connected` reads unexpired `harness_runtime_connection` leases, with
  a legacy fallback to the connect/disconnect timestamps while old replicas
  remain. `GET /harnesses/me` logs `harness_presence_disagreement`, which
  `infra/stacks/monitoring/monitors/harness-presence.ts` alerts on.
- Deleting stamps `deleted_at`; a trigger nulls its agents'
  `agent_configs.harness_id`, except on a computer's harness.
- At most one active login per provider per machine (partial unique index);
  `claude_mode` is derived, never stored. Only `record_account_login` and the
  control plane's notice methods write these tables.
- Hosted harnesses start with `allow_permission_bypass` on; paired machines keep
  it off until their owner turns it on.

## Related

- Docs: `docs/architecture/macro-computers.md`
- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/rust/security.md`
