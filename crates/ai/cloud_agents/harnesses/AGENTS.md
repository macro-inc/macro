# harnesses

Registration for user-run agent harnesses (macrod; "machines" in the product)
and hosted Macro computers: device-code pairing, the usable list and teammate
directory, team access, revocation, provider account logins, and the
bound-agent list the daemon reconciles from. Direct grants and access requests
are `crates/entities/access/access_requests` (`ShareEntityType::Harness`); other services
authorize through `authorize_harness(caller, id, HarnessPermission::…)`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- The SQL functions `harness_access_level` and `harness_can_run` are the one
  rule for access and running; check `harness_can_run` wherever something
  runs. Never authorize from `Harness.owner` on a computer harness: it belongs
  to the computer's team, and the recorded buyer confers nothing.
- Computer harnesses refuse team access changes, direct shares and deletion by
  owner or daemon (`HarnessError::ComputerHarness`, 409); releasing the
  computer retires them, and their agents stay bound for the release to delete.
- Trusted hosted entry points take no caller: only for in-process callers that
  already authorized the team admin, never an HTTP route.
- Hosted claims take the `hosted-enrollment:<computer UUID>` advisory guard
  before the harness lock and recheck the device-secret hash; retries rotate
  the secret or re-key while keeping owner, grants, bindings and identity.
- Approving a pairing refuses agent programs (`is_program_run`, 403); opening
  a machine needs a human session. Agents can ask, never grant.
- Keep `constant_time_eq` for token checks. `HostedPairing.device_secret`
  redacts and zeroizes; call `expose()` only at enrollment boundaries.
- `Harness.connected` reads unexpired `harness_runtime_connection` leases,
  with a legacy fallback to connect/disconnect timestamps while old replicas
  remain. `GET /harnesses/me` logs `harness_presence_disagreement`, which
  `infra/stacks/monitoring/monitors/harness-presence.ts` alerts on.
- Deleting stamps `deleted_at`; a trigger nulls its agents'
  `agent_configs.harness_id`, except on a computer's harness.
- At most one active login per provider per machine (partial unique index);
  `claude_mode` is derived, never stored. Only `record_account_login` and the
  control plane's notice methods write these tables.
- Hosted harnesses start with `allow_permission_bypass` on; paired machines
  keep it off until their owner turns it on.
- Turning `allow_permission_bypass` on (patch or pairing approval) takes the
  machine's own owner (`ensure_may_manage`'s `Manager::Owner`; a team owner
  of a shared machine may only turn it off) in a human app session
  (`CallerPresence::InApp`: session credential, not `is_program_run`).
  Turning it off stays open to every manager, programs included.

Design: `docs/architecture/macro-computers.md`.
