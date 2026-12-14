# codex_cloud_agents

Codex cloud transport and ACP conversations: the OpenAI cloud-task client and
the ACP adapter shared by the `codex-acp` binary and `codex_connection`'s
hosted sessions. Owner-bound connection storage and KMS encryption live in
`crates/ai/cloud_agents/codex_connection`, not here. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- `postgres_journal` compiles only under the `postgres` feature, which pulls
  in `agent_session` and `sqlx`; never add a plain `sqlx` dependency outside
  that feature gate.

## Checks

- `just rust-test -p codex_cloud_agents_core -p codex_cloud_agents_inbound -p codex_cloud_agents_outbound -p codex_cloud_agents_cli --features postgres` (`SQLX_OFFLINE`
  unset) for the Postgres journal.
