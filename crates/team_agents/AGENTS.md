# team_agents

## What it is

Agent teammates: AI members of a team, each a real Macro account with its own
Macro computer, workspace repository and mailbox, behind the
`enable-agent-teammates` flag. Served at `/team_agents` by
authentication_service; the browser network and proxy-pool routes run in
agent_harness_service.

## How it works

Invite (`POST /team_agents`) validates into a `TeamAgentInvite`, creates the
account and `team_agents` row in one transaction, adds the included seat,
creates the repo and buys the agent's (free) computer; a failure before the
purchase undoes the steps newest first. Credentials never ride in the
computer's enrollment: when macrod connects, the harness calls the internal
enrollment route and `issue_enrollment` mints a fresh API key and repo token
for it. Removal releases computer, keys, connections, mailbox, repository and
membership, each idempotent, seat last; the account stays deactivated.

## Start here

- `src/domain/service.rs`: invite, list and enrollment issuance;
  `src/domain/service/removal.rs`, `src/domain/service/profile.rs` beside it.
- `src/domain/ports.rs`: what the service needs, plus `TeamAgentManagers`.
- `src/domain/admission.rs`: whether the vault may admit an agent (fails closed).
- `src/domain/browser_proxies/lease.rs`: the proxy pool's pure lease decisions,
  tested with plain values; `src/outbound/pg_browser_proxies.rs` applies them.
- `src/domain/activity.rs`, `src/domain/tasks_changed.rs`: live status line and
  Tasks pane pushes to the agent's DM viewers.

## Scope

- Owns: agent accounts, `team_agents`, enrollment issuance, the residential
  proxy pool (`agent_browser_proxies`) and its events.
- Not here: computer lifecycle → `crates/hosted_runtimes`; membership and seats
  → `crates/teams`; repo server → `crates/agent_git`; agent runtime →
  `packages/muppet`, `packages/teammate`, `packages/starter-agent`.

## Checks

- `cargo test -p team_agents --all-features`

## Gotchas

- `POST /team_agents` refuses an agent's program (`is_program_run`, 403): it adds
  a member, mints a key and buys a computer.
- The flag is a rollout gate, never authorization. Enrollment checks the agent's
  creator (`agent_credentials::agent_teammates_enabled`), because PostHog
  targeting never matches an agent's own account.
- Never log or trace the agent's user id (it carries an email); use
  `agent_credentials::telemetry_id`. Proxy spans record ids and generations,
  never hosts or sign-ins.
- Invites are idempotent on `(team_id, purchase_key)`; a repeat before the
  computer is bought is a 409, and only the creating request may undo.
- Each enrollment rotates the API key and repo token so a lost guest can no
  longer act as the agent; operator redelivery mints beside the current key and
  retires it when the agent reports online with the new one.
- Browser network routes accept only the computer's browser network key, never
  the agent's Macro key (403), so the agent can't read a proxy's sign-in.
- Every lease or line change is one transaction under the pool's advisory lock
  (`POOL_LOCK`) that reads the database clock; keep decisions in `lease.rs` as
  pure functions of what the store read. An empty pool is expected: agents
  browse directly.
- Removal's connection revocation is not best effort (a failure fails the
  removal; rerun to finish), unlike mailbox deletion, which the email
  reconciler retries. `finish_removal` completes a half-done removal.
- `Phase::Destroying` is a released computer's terminal phase, not a stuck one;
  check `hosted_runtime_effect` for a pending Destroy.
- An agent's voice and persona live in its own repo (`voice.json`,
  `persona.json` under `config/`), committed through agent_git (`PATCH /team_agents/me`
  shares `apply_profile_change` behind the creator's rollout); an agent that
  wrote its own identity file ignores later job-description edits until it
  rewrites it.
- Admin mail oversight reads `outbound/email_service_mail.rs` (never creating a
  mailbox); the web Mail pane reads it over GraphQL
  (`crates/graphql_team_agent_mail`), not these REST routes.

## Related

- Docs: `docs/design/agent-teammates.md` · `docs/runbooks/agent-teammates-prod.md`
- `tooling/teammates_admin/AGENTS.md` (operator commands) ·
  `infra/stacks/monitoring/monitors/agent-browser-proxies.ts` (pool alerts)
- Rules: `.agents/rules/rust/architecture.md`
