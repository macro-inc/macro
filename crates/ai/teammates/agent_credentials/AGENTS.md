# agent_credentials

Validated bootstrap credentials shared by agent git, team-agent provisioning and
the standalone brain gateway, plus the agent teammates rollout check. Repo
tokens keep the `mrt_` + 64 hex format; agent API keys accept the user API key
format after validating `mak_` + 64 hex. No HTTP or authorization: a valid
shape grants no access, and the owning service still verifies hashes and
ownership. Parse strings at ingress and storage reads; use `expose` only for
credentials or persona configuration.

`rollout` is the one place an agent's own calls check `enable-agent-teammates`:
`agent_teammates_enabled` evaluates it for the agent's creator through the
`AgentCreators` port (fail closed). `PgAgentCreators` (`postgres` feature) reads
`team_agents.created_by`, falling back to the team's `owner_id` when the
creator's account is gone. `PgAgentCreators::seat_of` answers the same read with
the agent's team (`AgentSeat`): the brain authenticator bills an agent's model
calls to that creator, so rollout and billing share the one rule. Its
`agent_teammates.rollout` span records the agent and the outcome, or why it
failed closed.

## Checks

- `just rust-test -p agent_credentials --features postgres`.
- `just clippy -p agent_credentials --all-features --all-targets -- -D warnings`.

## Gotchas

- Keys and repo-token plaintext use zeroizing storage on drop.
- Debug must redact keys and hashes. Equality of fixed-length secrets and digests
  uses `constant_time_eq`, including ordinary `==`.
- Serde validates on input and preserves plain JSON strings. No unchecked parser.
