# team_agents

Agent teammates: AI team members, each a real Macro account with its own Macro
computer, workspace repository and mailbox, behind `enable-agent-teammates`.
Served at `/team_agents` by authentication_service, the browser network's
events route by agent_harness_service; admin: `proxy_admin`, `agent_admin`. Computers:
`hosted_runtimes`; seats: `teams`. Design:
[agent teammates](../../docs/design/agent-teammates.md); operations:
[prod runbook](../../docs/runbooks/agent-teammates-prod.md), `tooling/teammates_admin`.

## Gotchas

- Invite creates account+row in one tx, adds seat, creates repo and buys the
  computer; pre-purchase failures undo newest first, stopping to keep the
  account if keys/repo can't release (account deletion cascades those rows).
  Idempotent on `(team_id, purchase_key)` (409 before purchase).
- `POST /team_agents` refuses an agent's program (`is_program_run`, 403);
  `agent_admin` sends it as owner (internal key + id).
- The flag is a rollout gate, never authorization. Enrollment checks the
  agent's creator (`agent_credentials::agent_teammates_enabled`), because
  PostHog targeting never matches an agent's own account.
- Credentials never ride in enrollment: `issue_enrollment` mints them on connect
  and refuses a released computer (revoking its key and deleting its repo). Each
  enrollment rotates key+repo token; redelivery retires old on online report.
- Never log or trace the agent's user id (it carries an email); use
  `agent_credentials::telemetry_id`. Proxy spans record ids and generations,
  never hosts or sign-ins.
- No route hands out a proxy's sign-in: the harness holding a computer's guest
  socket asks the pool on its behalf (`caller_of`, `own_network`) and pushes
  the lease (`computers/guest/browser.rs`), so nothing the agent holds reads it.
- Every proxy lease or line change is one transaction under `POOL_LOCK` that
  reads the database clock; keep decisions in `browser_proxies/lease.rs` pure.
  An empty pool is expected: agents browse directly.
- Removal releases each resource idempotently, seat last; the account stays
  deactivated. Connection revocation is not best effort (rerun to finish),
  unlike mailbox deletion. `finish_removal` completes a half-done removal.
- `Phase::Destroying` is a released computer's terminal phase, not a stuck one;
  check `hosted_runtime_effect` for a pending Destroy.
- Voice and persona live in the agent's repo (`config/voice.json`,
  `config/persona.json`), committed through agent_git; an agent that wrote its
  own identity file ignores later job-description edits until it rewrites it.
- Admin mail oversight reads `outbound/email_service_mail.rs` and never creates
  a mailbox; the web Mail pane uses `graphql_team_agent_mail`, not REST.
- People (`domain::people`): owner only (programs, internal callers: 404).
  Records are the agent's pushed files, read live; Macro keeps nothing.
- `GET /team_agents/me/costs` and `/me/owner_time_zone` share `PATCH
  /team_agents/me` auth (agent's own key, creator's rollout); the zone is
  calendar_events' `PersonTimeZones`.
