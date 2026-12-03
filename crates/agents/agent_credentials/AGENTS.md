# agent_credentials

## What it is

Validated bootstrap credentials shared by agent git, team-agent provisioning and
the standalone brain gateway, and the agent teammates rollout for agent accounts. Repo tokens keep the existing `mrt_` + 64 hex format;
agent API keys accept the existing user API key format after validating `mak_` + 64 hex.

## Boundaries

No HTTP or authorization. Parse strings at ingress and storage reads;
use `expose` only for credentials or persona configuration. Possessing a valid
shape grants no access: the owning service still verifies hashes and ownership.

`rollout` is the one place an agent's own calls check `enable-agent-teammates`:
`agent_teammates_enabled` evaluates it for the agent's creator through the
`AgentCreators` port (fail closed). Its only persistence is `PgAgentCreators`
(`postgres` feature), one read of `team_agents.created_by`, falling back to the
team's `owner_id` when the creator's account is gone; `FakeAgentCreators` is
for tests. `PgAgentCreators::seat_of` answers the same read with the agent's
team (`AgentSeat`): the brain authenticator bills an agent's model calls to
that creator, so rollout and billing share the one rule. Wired by
agent_harness_service, authentication_service and email_service (agent
mailboxes, through `agent_mailbox`). Its `agent_teammates.rollout` span
records the agent and the outcome, or why it failed closed.

## Checks

- `cargo test -p agent_credentials --features postgres` (`SQLX_OFFLINE` unset).
- `cargo clippy -p agent_credentials --all-features --all-targets -- -D warnings`.

## Gotchas

- Keys and repo-token plaintext use zeroizing storage on drop.
- Debug must redact keys and hashes. Equality of fixed-length secrets and digests
  uses `constant_time_eq`, including ordinary `==`.
- Serde validates on input and preserves plain JSON strings. No unchecked parser.

## Related

- `crates/agents/agent_git`, `crates/agents/team_agents`, `crates/accounts/user_api_key`.
